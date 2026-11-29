FROM alpine
WORKDIR /app
ENV ENGINE=strix-box-v2
COPY hello.txt /app/hello.txt
RUN echo "layer-built-ok" > /app/stamp.txt
CMD ["sh", "-c", "cat /app/hello.txt && cat /app/stamp.txt && echo ENGINE=\"]
